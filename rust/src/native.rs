use crate::config::{string, ValueExt};
pub use crate::shell::{island_menu, reveal, IslandAction};
use raw_window_handle::{
    HandleError, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle,
};
use serde_json::{json, Value};
use std::{
    ffi::OsStr,
    mem::{size_of, zeroed},
    num::NonZeroIsize,
    os::windows::ffi::OsStrExt,
    path::PathBuf,
    ptr::{null, null_mut},
    sync::atomic::{AtomicU32, Ordering},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::*},
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK},
        Controls::Dialogs::*, HiDpi::*, Input::KeyboardAndMouse::*, Shell::*,
        WindowsAndMessaging::*,
    },
};

pub fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain(Some(0)).collect()
}
pub fn warn(s: &str) {
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(s).as_ptr(),
            wide("星叙 · Rust").as_ptr(),
            MB_OK | MB_ICONWARNING,
        );
    }
}
pub const WAKE: u32 = WM_APP + 20;
pub const TRAY: u32 = WM_APP + 21;
static TRAY_CHECKS: AtomicU32 = AtomicU32::new(0);
pub const RESTORE_ISLAND: usize = 10;
pub const REFRESH_TB: usize = 11;
pub const EXPLORER_READY:u32 = WM_APP + 33;
const RESTART_ITEM: usize = 9;
const HIDDEN_ISLAND: u32 = 1 << 11;
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum IslandAccess {
    Normal,
    Hidden,
    ClickThrough,
}
pub fn set_tray_checks(state: &serde_json::Value, access: IslandAccess) {
    let mut mask = 0;
    for (id, value) in [(2, &state["on"]["island"]), (3, &state["on"]["widgets"]), (6, &state["on"]["tb"]), (7, &state["on"]["tbw"]), (8, &state["settings"]["auto"])] {
        if value == true { mask |= 1 << id; }
    }
    match access {
        IslandAccess::Hidden => { mask &= !(1 << 2); mask |= HIDDEN_ISLAND; }
        IslandAccess::ClickThrough => mask |= 1 << RESTORE_ISLAND,
        IslandAccess::Normal => {}
    }
    TRAY_CHECKS.store(mask, Ordering::Relaxed);
}
pub const SHOW_CC: u32 = WM_APP + 22;
unsafe fn tray_menu() -> HMENU {
    let menu = CreatePopupMenu();
    let checks = TRAY_CHECKS.load(Ordering::Relaxed);
    let island_label = if checks & HIDDEN_ISLAND != 0 { "恢复显示灵动岛" } else { "显示灵动岛" };
    for (id, label) in [
        (1, "打开控制中心"), (2, island_label), (RESTORE_ISLAND, "恢复灵动岛鼠标交互"),
        (3, "显示桌面插件"), (6, "任务栏美化"), (7, "任务栏挂件"), (8, "开机自启动"),
        (REFRESH_TB,"刷新任务栏透明"), (RESTART_ITEM, "重启星叙"), (4, "退出星叙"),
    ] {
        let checked = checks & (1 << id) != 0;
        if id == RESTORE_ISLAND && !checked {
            continue;
        }
        let flags = if checked && id != RESTORE_ISLAND { MF_CHECKED } else { MF_UNCHECKED };
        AppendMenuW(menu, MF_STRING | flags, id, wide(label).as_ptr());
    }
    menu
}
#[test]
fn controller_dispatches_wake_display_and_explorer_restart(){
    initialize();
    let controller=Window::new("control","星叙 · 恢复测试",rect(0,0,0,0)).unwrap();
    unsafe {
        for (message,arg,output,param) in [
            (WM_POWERBROADCAST,4,SLEEP,SUSPENDED),
            (WM_POWERBROADCAST,18,SLEEP,SUSPENDED),
            (WM_DISPLAYCHANGE,0,DISPLAY,1),
            (RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()),0,EXPLORER_READY,controller.0 as usize)
        ]{
            SendMessageW(controller.0,message,arg,0);
            let mut m=zeroed();
            assert_ne!(PeekMessageW(&mut m,-1isize as HWND,output,output,PM_REMOVE),0);
            assert_eq!(m.wParam,param);
            if output==SLEEP{assert_eq!(m.lParam,(arg==4) as isize);}
        }
    }
}
#[test]
fn tray_menu_reflects_current_settings(){
    for flag in [true,false]{
        set_tray_checks(&serde_json::json!({"on":{"island":flag,"widgets":!flag,"tb":flag,"tbw":!flag},"settings":{"auto":flag}}), IslandAccess::Normal);
        unsafe{
            let menu=tray_menu();assert!(!menu.is_null());assert_eq!(GetMenuItemCount(menu),9);
            assert_eq!(GetMenuItemID(menu, 6), REFRESH_TB as u32);
            assert_eq!(GetMenuItemID(menu, 7), RESTART_ITEM as u32);
            for (id,want) in [(1,false),(2,flag),(3,!flag),(6,flag),(7,!flag),(8,flag),(4,false)]{
                assert_eq!(GetMenuState(menu,id,MF_BYCOMMAND)&MF_CHECKED!=0,want);
            }
            DestroyMenu(menu);
        }
    }
}
pub const CLOSE_VIEW: u32 = WM_APP + 23;
pub const QUIT: u32 = WM_APP + 24;
pub const TOGGLE: u32 = WM_APP + 25;
pub const DISPLAY: u32 = WM_APP + 26;
pub const SLEEP: u32 = WM_APP + 27;
const RESTART: u32 = WM_APP + 28;
pub const CLIPBOARD_CHANGE: u32 = WM_APP + 29;
const PIN_DESKTOP: u32 = WM_APP + 30;
const APPBAR_EVENT: u32 = WM_APP + 31;
pub const FOREGROUND: u32 = WM_APP + 32;

// Out-of-context hooks run on the registering UI thread. Only the foreground
// thread's top-level location changes matter (including borderless F11).
thread_local! {
    static WATCHED: std::cell::Cell<HWND> = const { std::cell::Cell::new(null_mut()) };
    static QUEUED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn queue_foreground() {
    QUEUED.with(|queued| {
        if !queued.replace(true) {
            unsafe {
                let tid = windows_sys::Win32::System::Threading::GetCurrentThreadId();
                PostThreadMessageW(tid, FOREGROUND, 0, 0);
            }
        }
    });
}

unsafe extern "system" fn on_foreground(
    _: HWINEVENTHOOK, event: u32, hwnd: HWND, object: i32, child: i32, _: u32, _: u32,
) {
    if event == EVENT_SYSTEM_FOREGROUND
        || ((object == 0 || object == -4) && child == 0 && WATCHED.with(|w| w.get() == hwnd))
    {
        queue_foreground();
    }
}

fn window_class(hwnd: HWND) -> String {
    if hwnd.is_null() { return String::new(); }
    let mut buf = [0u16; 128];
    let n = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

pub(crate) fn shell_surface(class: &str) -> bool {
    matches!(class, "Progman" | "WorkerW" | "SHELLDLL_DefView" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
}

// Desktop extensions can receive focus themselves, even when embedded under
// SHELLDLL_DefView with WS_POPUP. Follow parents, never owners: a standalone
// fullscreen player using the same window class must still trigger avoidance.
pub(crate) fn foreground_app_class(hwnd: HWND) -> Option<String> {
    let class = window_class(hwnd);
    if class.is_empty() || class == CLASS || shell_surface(&class) { return None; }
    let root = unsafe { GetAncestor(hwnd, GA_ROOT) };
    if root.is_null() || root == unsafe { GetShellWindow() } { return None; }
    if root != hwnd && shell_surface(&window_class(root)) { return None; }
    Some(class)
}

pub struct ForegroundWatch {
    checked: std::time::Instant,
    focus: HWINEVENTHOOK,
    location: HWINEVENTHOOK,
    thread: u32,
    appbar: APPBARDATA,
    registered: bool,
}

impl ForegroundWatch {
    pub fn new(controller: HWND) -> Self {
        unsafe {
            let mut appbar: APPBARDATA = zeroed();
            appbar.cbSize = size_of::<APPBARDATA>() as u32;
            appbar.hWnd = controller;
            appbar.uCallbackMessage = APPBAR_EVENT;
            // Register for shell notifications only. Never reserve work area.
            let registered = SHAppBarMessage(ABM_NEW, &mut appbar) != 0;
            let focus = SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND,
                null_mut(), Some(on_foreground), 0, 0, WINEVENT_OUTOFCONTEXT);
            Self { checked: std::time::Instant::now(), focus, location: null_mut(), thread: 0, appbar, registered }
        }
    }

    pub fn refresh(&mut self) -> (HWND, Option<RECT>) {
        self.checked = std::time::Instant::now();
        QUEUED.with(|queued| queued.set(false));
        unsafe {
            let w = GetForegroundWindow();
            let ignore = foreground_app_class(w).is_none();
            let thread = if ignore { 0 } else { GetWindowThreadProcessId(w, null_mut()) };
            WATCHED.with(|watch| watch.set(if ignore { null_mut() } else { w }));
            if thread != self.thread || (thread != 0 && self.location.is_null()) {
                if !self.location.is_null() { UnhookWinEvent(self.location); }
                self.thread = thread;
                self.location = if thread == 0 { null_mut() } else {
                    SetWinEventHook(EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE,
                        null_mut(), Some(on_foreground), 0, thread, WINEVENT_OUTOFCONTEXT)
                };
            }

            let mut bounds = zeroed();
            (w, (!ignore && GetWindowRect(w, &mut bounds) != 0).then_some(bounds))
        }
    }

    // WebView2 initialization and shell menus run nested message pumps.
    // The wake-up may have been dispatched there before our GetMessageW loop.
    pub fn pending(&self) -> bool {
        QUEUED.with(|q| q.get())
    }

    // A successful hook registration does not guarantee delivery. Some
    // accessibility-activated windows change bounds without a shell event.
    // Reconcile on the existing service tick, never start another timer.
    pub fn needs_fallback(&mut self, previous: HWND, bounds: Option<RECT>) -> bool {
        if self.focus.is_null() || (self.thread != 0 && self.location.is_null()) {
            return true;
        }
        if self.checked.elapsed() < std::time::Duration::from_millis(1500) {
            return false;
        }
        self.checked = std::time::Instant::now();
        unsafe {
            let current = GetForegroundWindow();
            if current != previous { return true; }
            if current.is_null() || self.thread == 0 { return false; }
            let mut rect = zeroed();
            if GetWindowRect(current, &mut rect) == 0 { return bounds.is_some(); }
            bounds.is_none_or(|b| (b.left,b.top,b.right,b.bottom) !=
                (rect.left,rect.top,rect.right,rect.bottom))
        }
    }
}

impl Drop for ForegroundWatch {
    fn drop(&mut self) {
        unsafe {
            if !self.focus.is_null() { UnhookWinEvent(self.focus); }
            if !self.location.is_null() { UnhookWinEvent(self.location); }
            if self.registered { SHAppBarMessage(ABM_REMOVE, &mut self.appbar); }
        }
        WATCHED.with(|w| w.set(null_mut()));
        QUEUED.with(|q| q.set(false));
    }
}
pub const LOCKED: usize = 1;
pub const SUSPENDED: usize = 2;
const CLASS: &str = "XingXu.Rust.Window";
static SHUTDOWN: AtomicU32 = AtomicU32::new(0);
pub fn shutdown_requested() -> bool {
    SHUTDOWN.load(Ordering::Relaxed) != 0
}
pub fn restart_requested() -> bool {
    SHUTDOWN.load(Ordering::Relaxed) == RESTART
}
unsafe extern "system" fn close_dialog(hwnd: HWND, include_unowned: LPARAM) -> BOOL {
    let mut class = [0u16; 16];
    let len = GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32);
    if String::from_utf16_lossy(&class[..len.max(0) as usize]) == "#32770"
        && (include_unowned != 0 || !GetWindow(hwnd, GW_OWNER).is_null())
    {
        PostMessageW(hwnd, WM_CLOSE, 0, 0);
    }
    1
}
pub fn initialize() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let class = wide(CLASS);
        let mut wc: WNDCLASSW = zeroed();
        wc.lpfnWndProc = Some(proc);
        wc.hInstance = GetModuleHandleW(null());
        wc.lpszClassName = class.as_ptr();
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        RegisterClassW(&wc);
    }
}
pub fn controller_title(profile: &std::path::Path) -> String {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    profile.to_string_lossy().to_lowercase().hash(&mut h);
    format!("星叙 Rust {:016x}", h.finish())
}
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let tid = windows_sys::Win32::System::Threading::GetCurrentThreadId();
    static CREATED:std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    if msg>=0xc000 && msg==*CREATED.get_or_init(||RegisterWindowMessageW(wide("TaskbarCreated").as_ptr())) {
        PostThreadMessageW(tid,EXPLORER_READY,hwnd as usize,0);
        return 0;
    }
    match msg {
        WM_MOUSEACTIVATE if GetWindowLongPtrW(hwnd,GWLP_USERDATA)==2 => MA_NOACTIVATE as isize,
        WM_ACTIVATE if wp & 0xffff != WA_INACTIVE as usize && GetWindowLongPtrW(hwnd, GWLP_USERDATA) == 1 => {
            PostMessageW(hwnd, PIN_DESKTOP, 0, 0);
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        PIN_DESKTOP => {
            pin_desktop(hwnd);
            0
        }
        WM_NCCALCSIZE if GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 & WS_THICKFRAME != 0 => 0,
        APPBAR_EVENT if wp == ABN_FULLSCREENAPP as usize => {
            queue_foreground();
            0
        }
        WM_CLOSE => {
            PostThreadMessageW(tid, CLOSE_VIEW, hwnd as usize, 0);
            0
        }
        WM_CLIPBOARDUPDATE => {
            PostThreadMessageW(tid, CLIPBOARD_CHANGE, 0, 0);
            0
        }
        WM_DISPLAYCHANGE | WM_SETTINGCHANGE | WM_DPICHANGED => {
            PostThreadMessageW(tid, DISPLAY, (msg != WM_SETTINGCHANGE) as usize, 0);
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        SHOW_CC => {
            PostThreadMessageW(tid, SHOW_CC, 0, 0);
            0
        }
        QUIT | RESTART => {
            SHUTDOWN.store(msg, Ordering::Relaxed);
            EnumThreadWindows(tid, Some(close_dialog), (msg == RESTART) as isize);
            PostThreadMessageW(tid, QUIT, 0, 0);
            0
        }
        WM_WTSSESSION_CHANGE if wp == 7 || wp == 8 => {
            PostThreadMessageW(tid, SLEEP, LOCKED, (wp == 7) as isize);
            0
        }
        WM_POWERBROADCAST if wp == 4 || wp == 18 => {
            PostThreadMessageW(tid, SLEEP, SUSPENDED, (wp == 4) as isize);
            1
        }
        WM_HOTKEY => {
            PostThreadMessageW(tid, TOGGLE, wp, 0);
            0
        }
        TRAY => {
            match lp as u32 {
                WM_LBUTTONUP => {
                    PostThreadMessageW(tid, SHOW_CC, 0, 0);
                }
                WM_RBUTTONUP => {
                    let menu = tray_menu();
                    let (x, y) = cursor();
                    SetForegroundWindow(hwnd);
                    let choice = TrackPopupMenu(
                        menu,
                        TPM_RETURNCMD | TPM_RIGHTBUTTON,
                        x,
                        y,
                        0,
                        hwnd,
                        null(),
                    );
                    DestroyMenu(menu);
                    match choice as usize {
                        1 => {
                            PostThreadMessageW(tid, SHOW_CC, 0, 0);
                        }
                        2 | 3 | 6 | 7 | 8 | RESTORE_ISLAND | REFRESH_TB => {
                            PostThreadMessageW(tid, TOGGLE, choice as usize, 0);
                        }
                        4 | RESTART_ITEM => {
                            PostMessageW(hwnd, if choice as usize == RESTART_ITEM { RESTART } else { QUIT }, 0, 0);
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
pub struct Window(pub HWND);
impl HasWindowHandle for Window {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let h = Win32WindowHandle::new(
            NonZeroIsize::new(self.0 as isize).ok_or(HandleError::Unavailable)?,
        );
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Win32(h)) })
    }
}
impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.0);
        }
    }
}
impl Window {
    pub fn new(role: &str, title: &str, r: RECT) -> std::io::Result<Self> {
        unsafe {
            let overlay = role != "cc" && role != "control";
            let style = if role=="bar-native" {
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE
            }else if role=="island-render" {
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_LAYERED | WS_EX_TRANSPARENT |
                    WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE
            } else if role == "desk" {
                WS_EX_TOOLWINDOW
            } else if role == "deskTop" {
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST
            } else if overlay {
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST
            } else if role == "control" {
                WS_EX_TOOLWINDOW
            } else {
                WS_EX_APPWINDOW
            };
            let hwnd = CreateWindowExW(
                style,
                wide(CLASS).as_ptr(),
                wide(title).as_ptr(),
                WS_POPUP | WS_CLIPCHILDREN | if role == "cc" { WS_THICKFRAME } else { 0 },
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            if hwnd.is_null() {
                return Err(std::io::Error::last_os_error());
            }
            if role == "cc" {
                // app.rc defines group icon 1. Shared resources live for the
                // module lifetime, including close/reopen of the WebView.
                for (kind, size) in [(ICON_BIG, SM_CXICON), (ICON_SMALL, SM_CXSMICON)] {
                    let side = GetSystemMetricsForDpi(size, GetDpiForWindow(hwnd));
                    let icon = LoadImageW(GetModuleHandleW(null()), 1usize as *const u16,
                        IMAGE_ICON, side, side, LR_SHARED);
                    if !icon.is_null() { SendMessageW(hwnd, WM_SETICON, kind as usize, icon as isize); }
                }
                // Preserve the full WebView client area; DWM owns the shadow outside it.
                let nc = DWMNCRP_ENABLED;
                DwmSetWindowAttribute(hwnd, DWMWA_NCRENDERING_POLICY as u32, (&nc as *const i32).cast(), 4);
                let margins = windows_sys::Win32::UI::Controls::MARGINS {
                    cxLeftWidth: 1, cxRightWidth: 1, cyTopHeight: 1, cyBottomHeight: 1,
                };
                DwmExtendFrameIntoClientArea(hwnd, &margins);
                let corners = DWMWCP_ROUND;
                DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE as u32, (&corners as *const i32).cast(), 4);
                let border = DWMWA_COLOR_NONE;
                DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR as u32, (&border as *const u32).cast(), 4);
                SetWindowPos(hwnd, null_mut(), 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            }
            if role == "desk" {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 1);
            }
            if overlay && role!="island-render" {
                let region = CreateRectRgn(0, 0, -1, -1);
                let blur = DWM_BLURBEHIND {
                    dwFlags: DWM_BB_ENABLE | DWM_BB_BLURREGION,
                    fEnable: 1,
                    hRgnBlur: region,
                    fTransitionOnMaximized: 0,
                };
                DwmEnableBlurBehindWindow(hwnd, &blur);
                DeleteObject(region);
            }
            Ok(Self(hwnd))
        }
    }
    pub fn rounded_frame(&self) -> bool {
        let mut pref = DWMWCP_DEFAULT;
        unsafe {
            DwmGetWindowAttribute(
                self.0,
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                (&mut pref as *mut i32).cast(),
                std::mem::size_of_val(&pref) as u32,
            ) >= 0 && pref == DWMWCP_ROUND
        }
    }
    pub fn show(&self, activate: bool) {
        unsafe {
            ShowWindow(
                self.0,
                if activate {
                    SW_RESTORE
                } else {
                    SW_SHOWNOACTIVATE
                },
            );
            if IsWindowVisible(self.0) == 0 {
                ShowWindow(self.0, if activate { SW_SHOW } else { SW_SHOWNOACTIVATE });
            }
            if activate {
                SetForegroundWindow(self.0);
            }
        }
    }
    // Explorer can move a taskbar above a topmost widget without changing
    // either window's bounds or visibility. Restore just this pair's order,
    // keeping menus and other overlays above them. Never activate either.
    pub fn restore_bar_order(&self, tray: HWND) {
        unsafe {
            if tray.is_null() || tray == self.0 { return; }
            let above = GetWindow(tray, GW_HWNDPREV);
            if above == self.0 { return; }
            // Do not move a widget that is already above the taskbar. Bound
            // the walk because windows can disappear/reorder while we look.
            let mut w = self.0;
            for _ in 0..128 {
                w = GetWindow(w, GW_HWNDPREV);
                if w.is_null() || w == self.0 { return; }
                if w != tray { continue; }
                if IsWindowVisible(tray) == 0
                    || GetWindowLongPtrW(tray, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST == 0
                    || GetWindow(tray, GW_HWNDPREV) != above { return; }
                let anchor = if above.is_null() { HWND_TOPMOST } else { above };
                SetWindowPos(self.0, anchor, 0, 0, 0, 0,
                    SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOOWNERZORDER);
                return;
            }
        }
    }
    pub fn fit(&self, r: RECT, role: &str) {
        unsafe {
            SetWindowPos(
                self.0,
                if role == "desk" {
                    HWND_BOTTOM
                } else {
                    HWND_TOPMOST
                },
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOACTIVATE,
            );
            if role == "desk" {
                pin_desktop(self.0);
            }
        }
    }
    pub fn input(&self, accept: bool) {
        unsafe {
            let ex = GetWindowLongPtrW(self.0, GWL_EXSTYLE) as u32;
            let next = if accept {
                ex & !WS_EX_TRANSPARENT
            } else {
                ex | WS_EX_TRANSPARENT | WS_EX_LAYERED
            };
            if next != ex {
                SetWindowLongPtrW(self.0, GWL_EXSTYLE, next as isize);
                if ex & WS_EX_LAYERED == 0 && next & WS_EX_LAYERED != 0 {
                    SetLayeredWindowAttributes(self.0, 0, 255, LWA_ALPHA);
                }
            }
        }
    }
    pub fn focus(&self, focus: bool) {
        unsafe {
            let ex = GetWindowLongPtrW(self.0, GWL_EXSTYLE) as u32;
            SetWindowLongPtrW(
                self.0,
                GWL_EXSTYLE,
                if focus {
                    ex & !WS_EX_NOACTIVATE
                } else {
                    ex | WS_EX_NOACTIVATE
                } as isize,
            );
            if focus {
                SetForegroundWindow(self.0);
            }
        }
    }
}
pub fn cursor() -> (i32, i32) {
    unsafe {
        let mut p = POINT::default_zero();
        GetCursorPos(&mut p);
        (p.x, p.y)
    }
}
trait ZeroPoint {
    fn default_zero() -> Self;
}
impl ZeroPoint for POINT {
    fn default_zero() -> Self {
        unsafe { zeroed() }
    }
}
pub fn down(v: i32) -> bool {
    unsafe { GetAsyncKeyState(v) < 0 }
}
pub fn primary_button() -> i32 {
    unsafe {
        if GetSystemMetrics(SM_SWAPBUTTON) != 0 {
            2
        } else {
            1
        }
    }
}
pub fn rect(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}
#[derive(Clone)]
pub struct Display {
    pub id: String,
    pub name: String,
    pub bounds: RECT,
    pub work: RECT,
    pub scale: f64,
    pub hz: u32,
}
pub fn topology_changed(old: &[Display], new: &[Display]) -> bool {
    old.len() != new.len() || old.iter().any(|a| !new.iter().any(|b|
        a.id == b.id && a.name == b.name && a.scale == b.scale &&
        (a.bounds.left, a.bounds.top, a.bounds.right, a.bounds.bottom) ==
        (b.bounds.left, b.bounds.top, b.bounds.right, b.bounds.bottom)))
}

fn horizontal_bar(mut bounds: RECT, tray_left: Option<i32>, scale: f64) -> Option<RECT> {
    let width = bounds.right - bounds.left;
    let height = bounds.bottom - bounds.top;
    if height <= 0 || width < height || f64::from(height) > 120. * scale { return None; }
    let right = tray_left.unwrap_or(bounds.right - (150. * scale).round() as i32);
    bounds.right = right.max(bounds.left + (100. * scale).round() as i32).min(bounds.right);
    Some(bounds)
}
// Inspect wallpaper surfaces hosted by the desktop shell. A running engine can
// render on just one monitor, or span several with a single child window.
pub fn live_wallpaper_displays(displays: &[Display]) -> std::collections::HashSet<String> {
    unsafe extern "system" fn surface(hwnd: HWND, data: LPARAM) -> BOOL {
        let name = window_class(hwnd);
        if name.starts_with("WPE") && name.contains("Wallpaper") && IsWindowVisible(hwnd) != 0 {
            let mut r: RECT = zeroed();
            if GetWindowRect(hwnd, &mut r) != 0 {
                (*(data as *mut Vec<RECT>)).push(r);
            }
        }
        1
    }
    unsafe extern "system" fn desktop(hwnd: HWND, data: LPARAM) -> BOOL {
        if matches!(window_class(hwnd).as_str(), "WorkerW" | "Progman") {
            EnumChildWindows(hwnd, Some(surface), data);
        }
        1
    }
    let mut areas: Vec<RECT> = Vec::new();
    unsafe { EnumWindows(Some(desktop), &mut areas as *mut _ as LPARAM) };
    displays
        .iter()
        .filter(|d| {
            let x = (d.bounds.left + d.bounds.right) / 2;
            let y = (d.bounds.top + d.bounds.bottom) / 2;
            areas
                .iter()
                .any(|r| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
        })
        .map(|d| d.id.clone())
        .collect()
}
impl Display {
    pub fn dip(&self, v: i32) -> i32 {
        (v as f64 / self.scale).round() as i32
    }
    pub fn area(&self, r: RECT) -> Value {
        json!({"x":self.dip(r.left),"y":self.dip(r.top),"width":self.dip(r.right-r.left),"height":self.dip(r.bottom-r.top)})
    }
    pub fn island(&self, s: &Value, offset_percent: i64) -> RECT {
        let b = self.bounds;
        let z = s["scale"].num(100.) / 100.;
        let side = s["edge"] != "top";
        let gap = if s["form"] == "notch" {
            0.
        } else {
            s["gap"].num(8.)
        };
        let w = (if side {
            if s["renderer"]=="native" {424.} else if s["style"] != "workbench" {
                408.
            } else {
                332.
            }
        } else {
            424.
        } + if side { gap } else { 0. })
            * z
            + 64. * z.max(1.);
        let h = (if side { 276. } else { 204. + gap }) * z + 64. * z.max(1.);
        let width = (w.ceil() * self.scale).round() as i32;
        let height = (h.ceil() * self.scale).round() as i32;
        let (bw, bh) = (b.right - b.left, b.bottom - b.top);
        let (w, h) = (width.min(bw), height.min(bh));
        let offset = 0.5 + offset_percent as f64 / 100.;
        let along = |n: i32, sz: i32| {
            ((n as f64 * offset - sz as f64 / 2.).round() as i32).clamp(0, n - sz)
        };
        rect(
            b.left
                + if side {
                    if s["edge"] == "right" {
                        bw - w
                    } else {
                        0
                    }
                } else {
                    along(bw, w)
                },
            b.top + if side { along(bh, h) } else { 0 },
            w,
            h,
        )
    }
    pub fn bar(&self) -> Option<(HWND, RECT)> {
        unsafe {
            let class = if self.id == "primary" {
                windows_sys::w!("Shell_TrayWnd")
            } else {
                windows_sys::w!("Shell_SecondaryTrayWnd")
            };
            let mut last = null_mut();
            loop {
                last = FindWindowExW(null_mut(), last, class, null());
                if last.is_null() {
                    break;
                }
                let mut r: RECT = zeroed();
                if GetWindowRect(last, &mut r) == 0 { continue; }
                let (x, y) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
                if x >= self.bounds.left
                    && x < self.bounds.right
                    && y >= self.bounds.top
                    && y < self.bounds.bottom
                {
                    let tray =
                        FindWindowExW(last, null_mut(), windows_sys::w!("TrayNotifyWnd"), null());
                    let mut t: RECT = zeroed();
                    let tray_left = (!tray.is_null() && GetWindowRect(tray, &mut t) != 0)
                        .then_some(t.left);
                    return horizontal_bar(r, tray_left, self.scale).map(|bounds| (last, bounds));
                }
            }
            None
        }
    }
}
pub fn displays() -> Vec<Display> {
    unsafe extern "system" fn visit(h: HMONITOR, _: HDC, _: *mut RECT, p: LPARAM) -> BOOL {
        unsafe {
            let mut m: MONITORINFOEXW = zeroed();
            m.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            if GetMonitorInfoW(h, &mut m.monitorInfo) == 0 {
                return 1;
            }
            let primary = m.monitorInfo.dwFlags & 1 != 0;
            let name = String::from_utf16_lossy(
                &m.szDevice[..m.szDevice.iter().position(|c| *c == 0).unwrap_or(32)],
            );
            let mut dpi = 96;
            let mut dy = 96;
            GetDpiForMonitor(h, MDT_EFFECTIVE_DPI, &mut dpi, &mut dy);
            let mut mode: DEVMODEW = zeroed();
            mode.dmSize = size_of::<DEVMODEW>() as u16;
            EnumDisplaySettingsW(m.szDevice.as_ptr(), ENUM_CURRENT_SETTINGS, &mut mode);
            let id = if primary {
                "primary".to_owned()
            } else {
                crate::display_id::monitor(&name)
            };
            (*(p as *mut Vec<Display>)).push(Display {
                id,
                name,
                bounds: m.monitorInfo.rcMonitor,
                work: m.monitorInfo.rcWork,
                scale: (dpi as f64 / 96.).max(0.5),
                hz: mode.dmDisplayFrequency.max(1),
            });
            1
        }
    }
    let mut v: Vec<Display> = vec![];
    unsafe {
        EnumDisplayMonitors(null_mut(), null(), Some(visit), &mut v as *mut _ as isize);
    }
    v.sort_by_key(|d| (d.id != "primary", d.bounds.left));
    v
}
pub fn select<'a>(ds: &'a [Display], id: &Value) -> &'a Display {
    ds.iter().find(|d| d.id == string(id)).unwrap_or(&ds[0])
}
pub struct Tray(NOTIFYICONDATAW, HICON);
impl Tray {
    pub fn restore(&self) { unsafe { Shell_NotifyIconW(NIM_ADD,&self.0); } }
    pub fn new(w: HWND, icon: &std::path::Path, hotkeys: bool) -> std::io::Result<Self> {
        unsafe {
            let h = LoadImageW(
                null_mut(),
                wide(icon).as_ptr(),
                IMAGE_ICON,
                0,
                0,
                LR_LOADFROMFILE | LR_DEFAULTSIZE,
            ) as HICON;
            let mut n: NOTIFYICONDATAW = zeroed();
            n.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
            n.hWnd = w;
            n.uID = 1;
            n.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
            n.uCallbackMessage = TRAY;
            n.hIcon = if h.is_null() {
                LoadIconW(null_mut(), IDI_APPLICATION)
            } else {
                h
            };
            let tip = wide("星叙 · Rust");
            n.szTip[..tip.len()].copy_from_slice(&tip);
            if Shell_NotifyIconW(NIM_ADD, &n) == 0 {
                return Err(std::io::Error::last_os_error());
            }
            if hotkeys {
                for (id, k) in [(2, b'I'), (3, b'D'), (5, b'L'), (6, b'T')] {
                    RegisterHotKey(w, id, MOD_ALT | MOD_SHIFT | MOD_NOREPEAT, k.into());
                }
            }
            Ok(Self(n, h))
        }
    }
}
impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &self.0);
            if !self.1.is_null() {
                DestroyIcon(self.1);
            }
        }
    }
}
pub fn pick(owner: HWND, save: bool, multiple: bool, kind: &str) -> Vec<PathBuf> {
    unsafe {
        let filter: Vec<u16> = match kind {
            "config" => "星叙配置 (*.json)\0*.json\0\0",
            "cover" => "图片\0*.png;*.jpg;*.jpeg;*.bmp;*.webp;*.gif;*.avif\0\0",
            "sticker" => "贴纸图片\0*.gif;*.webp;*.png;*.jpg;*.jpeg;*.apng;*.svg\0\0",
            _ => "所有文件\0*.*\0\0",
        }
        .encode_utf16()
        .collect();
        let mut buf = vec![0u16; 65536];
        if save {
            let n = wide("星叙配置.json");
            buf[..n.len()].copy_from_slice(&n);
        }
        let mut f: OPENFILENAMEW = zeroed();
        f.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        f.hwndOwner = owner;
        f.lpstrFilter = filter.as_ptr();
        f.lpstrFile = buf.as_mut_ptr();
        f.nMaxFile = buf.len() as u32;
        let ext = wide("json");
        if kind == "config" {
            f.lpstrDefExt = ext.as_ptr();
        }
        f.Flags = OFN_EXPLORER
            | OFN_NOCHANGEDIR
            | OFN_DONTADDTORECENT
            | if save {
                OFN_OVERWRITEPROMPT
            } else {
                OFN_FILEMUSTEXIST
            }
            | if multiple { OFN_ALLOWMULTISELECT } else { 0 };
        let ok = if save {
            GetSaveFileNameW(&mut f)
        } else {
            GetOpenFileNameW(&mut f)
        };
        if ok == 0 {
            return vec![];
        }
        let mut parts = buf
            .split(|c| *c == 0)
            .take_while(|s| !s.is_empty())
            .map(String::from_utf16_lossy);
        let base = PathBuf::from(parts.next().unwrap_or_default());
        let rest: Vec<_> = parts.map(|s| base.join(s)).collect();
        if rest.is_empty() {
            vec![base]
        } else {
            rest
        }
    }
}
pub fn open(p: &str) -> bool {
    unsafe {
        ShellExecuteW(
            null_mut(),
            wide("open").as_ptr(),
            wide(p).as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        ) as isize
            > 32
    }
}
pub unsafe fn pin_desktop(hwnd: HWND) {
    let prog = FindWindowW(wide("Progman").as_ptr(), null());
    let view = wide("SHELLDLL_DefView");
    let mut host = prog;
    if FindWindowExW(prog, null_mut(), view.as_ptr(), null()).is_null() {
        let mut w = null_mut();
        let class = wide("WorkerW");
        loop {
            w = FindWindowExW(null_mut(), w, class.as_ptr(), null());
            if w.is_null() {
                break;
            }
            if !FindWindowExW(w, null_mut(), view.as_ptr(), null()).is_null() {
                host = w;
                break;
            }
        }
    }
    if host.is_null() {
        return;
    }
    let mut anchor = GetWindow(host, GW_HWNDPREV);
    for _ in 0..40 {
        if anchor.is_null() || anchor == hwnd {
            return;
        }
        if SetWindowPos(
            hwnd,
            anchor,
            0,
            0,
            0,
            0,
            SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
        ) != 0
        {
            return;
        }
        anchor = GetWindow(anchor, GW_HWNDPREV);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn taskbar_reorders_without_resizing_or_displacing_overlays() {
        initialize();
        let r = rect(-30000, -30000, 100, 40);
        let make = || {
            let w = Window::new("bar-native", "bar stacking test", r).unwrap();
            w.show(false);
            w.fit(r, "bar");
            w
        };
        let bar = make();
        let between = make();
        let tray = make();
        let overlay = make();
        let order = || unsafe {
            let mut seen = Vec::new();
            let mut h = GetTopWindow(null_mut());
            for _ in 0..1024 {
                if h.is_null() { break; }
                if [bar.0, between.0, tray.0, overlay.0].contains(&h) { seen.push(h); }
                if seen.len() == 4 { break; }
                h = GetWindow(h, GW_HWNDNEXT);
            }
            seen
        };
        assert_eq!(order(), [overlay.0, tray.0, between.0, bar.0]);
        bar.restore_bar_order(tray.0);
        assert_eq!(order(), [overlay.0, bar.0, tray.0, between.0]);
        bar.restore_bar_order(tray.0);
        bar.restore_bar_order(between.0);
        assert_eq!(order(), [overlay.0, bar.0, tray.0, between.0]);
        unsafe {
            let mut rect = zeroed();
            assert_ne!(GetWindowRect(bar.0, &mut rect), 0);
            assert_eq!((rect.left, rect.top, rect.right, rect.bottom), (r.left, r.top, r.right, r.bottom));
            assert_ne!(GetWindowLongPtrW(bar.0, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST, 0);
        }
    }
    #[test]
    fn desktop_children_do_not_trigger_fullscreen_or_fps() {
        unsafe {
            // Hidden test windows on our own thread. No changes to Explorer or focus.
            let instance = GetModuleHandleW(null());
            let name = wide("WorkerW");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(DefWindowProcW), hInstance: instance,
                lpszClassName: name.as_ptr(), ..zeroed()
            };
            assert_ne!(RegisterClassW(&wc), 0);
            let make = |class: &str, style, parent| {
                let w = CreateWindowExW(0, wide(class).as_ptr(), null(), style,
                    -2560, 0, 2560, 1440, parent, null_mut(), instance, null());
                assert!(!w.is_null());
                w
            };
            let desktop = make("WorkerW", WS_POPUP, null_mut());
            let view = make("STATIC", WS_CHILD, desktop);
            let surface = make("STATIC", WS_CHILD, view);
            let app = make("STATIC", WS_POPUP, null_mut());
            let owned = make("STATIC", WS_POPUP, desktop);
            assert!(foreground_app_class(desktop).is_none());
            assert!(foreground_app_class(view).is_none());
            assert!(foreground_app_class(surface).is_none());
            assert!(foreground_app_class(app).is_some());
            assert!(foreground_app_class(owned).is_some());
            assert!(foreground_app_class(null_mut()).is_none());
            DestroyWindow(app);
            DestroyWindow(desktop);
            UnregisterClassW(name.as_ptr(), instance);
        }
    }
    #[test]
    #[ignore="requires a running Windows desktop with embedded desktop extensions"]
    fn live_desktop_surfaces() {
        struct Check { screens: Vec<Display>, count: usize, rejected: usize }
        unsafe extern "system" fn visit(w: HWND, data: LPARAM) -> BOOL {
            let mut r: RECT = zeroed();
            if IsWindowVisible(w) == 0 || GetWindowRect(w, &mut r) == 0 { return 1; }
            let check = &mut *(data as *mut Check);
            let class = window_class(w);
            if !shell_surface(&class) && check.screens.iter().any(|d| {
                let b = d.bounds;
                r.left <= b.left && r.top <= b.top && r.right >= b.right && r.bottom >= b.bottom
            }) {
                let rejected = foreground_app_class(w).is_none();
                check.count += 1;
                check.rejected += usize::from(rejected);
                eprintln!("{class} {}x{} desktop={rejected}", r.right-r.left, r.bottom-r.top);
            }
            1
        }
        unsafe extern "system" fn shell(w: HWND, data: LPARAM) -> BOOL {
            if matches!(window_class(w).as_str(), "Progman" | "WorkerW") {
                EnumChildWindows(w, Some(visit), data);
            }
            1
        }
        unsafe {
            let old = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let mut check = Check { screens: displays(), count: 0, rejected: 0 };
            EnumWindows(Some(shell), &mut check as *mut _ as LPARAM);
            SetThreadDpiAwarenessContext(old);
            assert!(check.count > 0);
            assert_eq!(check.rejected, check.count);
        }
    }
    #[test]
    fn taskbar_widget_bounds_and_monitor_changes() {
        let bar = rect(-2560, -60, 2560, 60);
        let r = horizontal_bar(bar, None, 1.5).unwrap();
        assert_eq!((r.left,r.top,r.right,r.bottom),(-2560,-60,-225,0));
        assert_eq!(horizontal_bar(bar, Some(-420), 1.5).unwrap().right, -420);
        assert!(horizontal_bar(rect(0, 0, 48, 1440), None, 1.).is_none());
        assert!(horizontal_bar(rect(0, 0, 2000, 181), None, 1.5).is_none());
        assert!(horizontal_bar(rect(0, 0, 0, 0), None, 1.).is_none());
        let a = Display{id:"primary".into(),name:"A".into(),bounds:rect(0,0,1920,1080),work:rect(0,0,1920,1040),scale:1.,hz:60};
        let mut b = a.clone();
        b.work.bottom -= 10;
        assert!(!topology_changed(std::slice::from_ref(&a),std::slice::from_ref(&b)));
        b.scale = 1.5;
        assert!(topology_changed(std::slice::from_ref(&a),std::slice::from_ref(&b)));
        assert!(topology_changed(&[a,b], &[]));
    }
    #[test]
    fn negative_origin_scaled_island() {
        let d = Display {
            id: "2".into(),
            name: "test".into(),
            bounds: rect(-2560, -180, 2560, 1440),
            work: rect(-2560, -180, 2560, 1380),
            scale: 1.5,
            hz: 120,
        };
        let mut s = crate::config::defaults(1920)["island"].clone();
        s["edge"] = json!("right");
        let r = d.island(&s, 0);
        assert_eq!(r.right, 0);
        assert!(r.left < 0 && r.top >= -180 && r.bottom <= 1260);
        s["edge"] = json!("top");
        let r = d.island(&s, 0);
        assert_eq!(r.top, -180);
        assert!((r.left + r.right + 2560).abs() <= 2);
    }
}
