#![windows_subsystem = "windows"]
mod assets;
mod asset_cache;
mod bar_native;
mod bitmap;
mod clipboard;
mod commands;
mod config;
mod display_id;
mod drag;
mod edit;
mod fps;
mod host;
mod identity;
mod island_native;
mod mailbox;
mod media;
mod native;
mod services;
mod shell;
mod sticker;
mod system;
mod taskbar;
mod vault;
mod widgets;
use std::{env, fs, path::PathBuf};
fn main() {
    let mut args = env::args_os().skip(1);
    if args.len()==1 && env::args_os().nth(1).as_deref()==Some(std::ffi::OsStr::new("--claude-statusline")) {
        widgets::claude_statusline();
        return;
    }
    let mut profile = None;
    let mut uninstall = false;
    let mut restore_login = false;
    let mut media_worker = false;
    let mut activated = false;
    let (mut hidden, mut smoke, mut restore, mut quit) = (false, false, false, false);
    while let Some(a) = args.next() {
        match a.to_str() {
            Some("--profile") => {
                profile = args.next().map(PathBuf::from);
                if profile.is_none() {
                    native::warn("--profile 需要指定目录。");
                    std::process::exit(2)
                }
            }
            Some("--quit") => quit = true,
            Some("--hidden") => hidden = true,
            Some("--identity-activated") => activated = true,
            Some("--smoke-test") => smoke = true,
            Some("--restore-taskbar") => restore = true,
            Some("--media-worker") => media_worker = true,
            Some("--restore-autostart") => restore_login = true,
            Some("--uninstall-cleanup") => {
                restore = true;
                uninstall = true;
            }
            _ => {
                native::warn("支持参数 --hidden、--profile <目录>、--smoke-test");
                std::process::exit(2)
            }
        }
    }
    let isolated = profile.is_some();
    if smoke && !isolated {
        native::warn("页面自检需要独立的 --profile 目录。");
        std::process::exit(2)
    }
    let Some(p) = profile
        .or_else(|| env::var_os("APPDATA").map(|dir| PathBuf::from(dir).join("XingXu-Rust")))
    else {
        native::warn("找不到用户配置目录，请使用 --profile 指定目录。");
        std::process::exit(2)
    };
    let p = std::path::absolute(p).unwrap_or_else(|e| {
        native::warn(&e.to_string());
        std::process::exit(2)
    });
    if media_worker {
        if !isolated || media::run(&p).is_err() {
            std::process::exit(1)
        }
        return;
    }
    if restore_login {
        if !isolated && taskbar::autostart(true).is_err() {
            std::process::exit(1)
        }
        return;
    }
    if quit {
        if let Ok(profile) = p.canonicalize() {
            unsafe {
                use windows_sys::Win32::UI::WindowsAndMessaging::*;
                let title = native::wide(native::controller_title(&profile));
                let hwnd = FindWindowW(native::wide("XingXu.Rust.Window").as_ptr(), title.as_ptr());
                if !hwnd.is_null() {
                    use windows_sys::Win32::{
                        Foundation::{CloseHandle, WAIT_OBJECT_0},
                        System::Threading::*,
                    };
                    let mut pid = 0;
                    GetWindowThreadProcessId(hwnd, &mut pid);
                    let handle = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
                    if handle.is_null() {
                        if IsWindow(hwnd) != 0 {
                            std::process::exit(1)
                        }
                        return;
                    }
                    PostMessageW(hwnd, native::QUIT, 0, 0);
                    let stopped = WaitForSingleObject(handle, 15000) == WAIT_OBJECT_0;
                    CloseHandle(handle);
                    if !stopped {
                        std::process::exit(1)
                    }
                }
            }
        }
        return;
    }
    if restore {
        if uninstall && !isolated && taskbar::autostart(false).is_err() {
            std::process::exit(1)
        }
        if let Err(e) = taskbar::Taskbar::new(&p).restore() {
            native::warn(&e.to_string());
            std::process::exit(1)
        }
        return;
    }
    if !isolated && !activated && identity::activate_registered_copy(hidden) {
        return;
    }
    let result = host::run(p.clone(), hidden, smoke, isolated).and_then(|action| {
        if let host::ExitAction::Restart { hidden } = action {
            let launch = env::current_exe().and_then(|exe| {
                let mut cmd = std::process::Command::new(exe);
                if isolated { cmd.arg("--profile").arg(&p); }
                if hidden { cmd.arg("--hidden"); }
                cmd.spawn()
            });
            launch.map_err(|e| format!("无法重启星叙，请从原安装位置重新打开。\n{e}"))?;
        }
        Ok(())
    });
    if let Err(e) = result {
        let _ = fs::write(p.join("startup-error.txt"), &e);
        if !smoke {
            native::warn(&e);
        }
        std::process::exit(1)
    }
}
