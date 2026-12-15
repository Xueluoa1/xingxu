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
        (RESTART_ITEM, "重启星叙"), (4, "退出星叙"),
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
fn tray_menu_reflects_current_settings(){
    for flag in [true,false]{
        set_tray_checks(&serde_json::json!({"on":{"island":flag,"widgets":!flag,"tb":flag,"tbw":!flag},"settings":{"auto":flag}}), IslandAccess::Normal);
        unsafe{
            let menu=tray_menu();assert!(!menu.is_null());assert_eq!(GetMenuItemCount(menu),8);
            assert_eq!(GetMenuItemID(menu, 6), RESTART_ITEM as u32);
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
    match msg {
        WM_ACTIVATE if wp & 0xffff != WA_INACTIVE as usize && GetWindowLongPtrW(hwnd, GWLP_USERDATA) == 1 => {
            PostMessageW(hwnd, PIN_DESKTOP, 0, 0);
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        PIN_DESKTOP => {
            pin_desktop(hwnd);
            0
        }
        WM_NCCALCSIZE if GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 & WS_THICKFRAME != 0 => 0,
        WM_CLOSE => {
            PostThreadMessageW(tid, CLOSE_VIEW, hwnd as usize, 0);
            0
        }
        WM_CLIPBOARDUPDATE => {
            PostThreadMessageW(tid, CLIPBOARD_CHANGE, 0, 0);
            0
        }
        WM_DISPLAYCHANGE | WM_SETTINGCHANGE | WM_DPICHANGED => {
            PostThreadMessageW(tid, DISPLAY, (msg == WM_DISPLAYCHANGE) as usize, 0);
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
                        2 | 3 | 6 | 7 | 8 | RESTORE_ISLAND => {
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
            let style = if role == "desk" {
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
            if overlay {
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
    unsafe fn class(hwnd: HWND) -> String {
        let mut buf = [0; 128];
        let n = GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        String::from_utf16_lossy(&buf[..n as usize])
    }
    unsafe extern "system" fn surface(hwnd: HWND, data: LPARAM) -> BOOL {
        let name = class(hwnd);
        if name.starts_with("WPE") && name.contains("Wallpaper") && IsWindowVisible(hwnd) != 0 {
            let mut r: RECT = zeroed();
            if GetWindowRect(hwnd, &mut r) != 0 {
                (*(data as *mut Vec<RECT>)).push(r);
            }
        }
        1
    }
    unsafe extern "system" fn desktop(hwnd: HWND, data: LPARAM) -> BOOL {
        if matches!(class(hwnd).as_str(), "WorkerW" | "Progman") {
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
            if s["style"] != "workbench" {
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
    pub fn bar(&self) -> Option<RECT> {
        unsafe {
            let primary = self.id == "primary";
            let class = wide(if primary {
                "Shell_TrayWnd"
            } else {
                "Shell_SecondaryTrayWnd"
            });
            let mut last = null_mut();
            loop {
                last = FindWindowExW(null_mut(), last, class.as_ptr(), null());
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
                        FindWindowExW(last, null_mut(), wide("TrayNotifyWnd").as_ptr(), null());
                    let mut t: RECT = zeroed();
                    let tray_left = (!tray.is_null() && GetWindowRect(tray, &mut t) != 0)
                        .then_some(t.left);
                    return horizontal_bar(r, tray_left, self.scale);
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
            "sticker" => "贴纸图片\0*.gif;*.webp;*.png;*.apng;*.svg\0\0",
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
