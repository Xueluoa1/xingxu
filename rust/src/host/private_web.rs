//! One reusable runtime directory for independent, stateless local UI sessions.
//! Never copy a daily profile or manually install browser components.
#[cfg(test)]
use crate::config;
use std::{
    fs,
    io::{self, Read, Seek, Write},
    os::windows::{fs::OpenOptionsExt, io::{FromRawHandle, OwnedHandle}},
    path::{Path, PathBuf},
};
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_13;
use windows::core::Interface;
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_INVALID_PARAMETER, WAIT_OBJECT_0};
use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
use wry::{WebView, WebViewExtWindows};

pub(super) struct Lease {
    pub path: PathBuf,
    lock: fs::File,
    browser: Option<OwnedHandle>,
}

impl Lease {
    pub fn acquire(profile: &Path) -> Option<Self> {
        // Keep existing user data folders, including persistent custom profiles, intact.
        if profile.join("WebView2").try_exists().ok()? { return None }
        let local = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
        if !local.is_absolute() { return None }
        let dir = crate::asset_cache::private_folder(&local, "XingXu-Rust").ok()?;
        Self::open(&dir)
    }

    fn open(dir: &Path) -> Option<Self> {
        let path = crate::asset_cache::private_folder(dir, "PrivateWebRuntime").ok()?;
        let file = path.join("session.lock");
        let mut lock = fs::OpenOptions::new().read(true).write(true).create(true)
            .truncate(false).share_mode(0).custom_flags(0x00200000) // FILE_FLAG_OPEN_REPARSE_POINT
            .open(file).ok()?;
        // The host can exit before its browser. Never join a previous InPrivate session.
        if lock.metadata().ok()?.len() != 0 {
            let mut bytes = [0; 4];
            lock.read_exact(&mut bytes).ok()?;
            let pid = u32::from_le_bytes(bytes);
            unsafe {
                let handle = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
                if handle.is_null() {
                    if GetLastError() != ERROR_INVALID_PARAMETER { return None }
                } else {
                    let stopped = WaitForSingleObject(handle, 0) == WAIT_OBJECT_0;
                    CloseHandle(handle);
                    if !stopped { return None }
                }
            }
        }
        Some(Self { path, lock, browser: None })
    }

    fn record(&mut self, pid: u32) -> io::Result<()> {
        self.lock.rewind()?;
        self.lock.write_all(&pid.to_le_bytes())?;
        self.lock.flush()
    }

    pub fn track(&mut self, pid: u32) -> Option<()> {
        self.record(pid).ok()?;
        let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
        if handle.is_null() { return None }
        self.browser = Some(unsafe { OwnedHandle::from_raw_handle(handle) });
        Some(())
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        use std::os::windows::io::AsRawHandle;
        // App drops its controllers and environment before this lease. Wait only on
        // host exit, never on a control-center close or while the island is animating.
        if let Some(browser) = &self.browser {
            if unsafe { WaitForSingleObject(browser.as_raw_handle(), 1500) } == WAIT_OBJECT_0 {
                let _ = self.lock.set_len(0);
            }
        }
    }
}

pub(super) fn private_pid(web: &WebView) -> Option<u32> {
    unsafe {
        let view = web.controller().CoreWebView2().ok()?;
        let mut private = windows::core::BOOL::default();
        view.cast::<ICoreWebView2_13>().ok()?.Profile().ok()?
            .IsInPrivateModeEnabled(&mut private).ok()?;
        if !private.as_bool() { return None }
        let mut pid = 0;
        view.BrowserProcessId(&mut pid).ok()?;
        (pid != 0).then_some(pid)
    }
}

#[test]
fn exclusive_until_previous_browser_exits() {
    let dir = std::env::temp_dir().join(format!("xingxu-lease-{}-{}", std::process::id(), config::now()));
    fs::create_dir(&dir).unwrap();
    let mut first = Lease::open(&dir).unwrap();
    assert!(Lease::open(&dir).is_none());
    first.record(std::process::id()).unwrap();
    drop(first);
    assert!(Lease::open(&dir).is_none());
    fs::remove_file(dir.join("PrivateWebRuntime/session.lock")).unwrap();
    fs::remove_dir(dir.join("PrivateWebRuntime")).unwrap();
    fs::remove_dir(dir).unwrap();
}
