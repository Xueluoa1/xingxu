//! Host startup, Win32 message loop and shutdown.
use super::{system, App, Bus, ExitAction};
use crate::{
    config::{self, string},
    native::{self, IslandAccess, Window},
    services::Services,
};
use serde_json::{json, Value};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    fs, io,
    os::windows::io::{FromRawHandle, OwnedHandle},
    path::PathBuf,
    ptr::null_mut,
    rc::Rc,
    sync::mpsc,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*, System::Threading::GetCurrentThreadId, UI::WindowsAndMessaging::*,
};

pub(super) fn smoke_result(
    report: &HashMap<String, Value>,
    errors: &[String],
    has_bar: bool,
    elapsed: Duration,
) -> Option<Value> {
    const ROLES: [&str; 5] = ["cc", "desk", "deskTop", "island", "bar"];
    let complete = ROLES.iter().all(|role| report.contains_key(*role));
    if !complete && has_bar && elapsed < Duration::from_secs(35) {
        return None;
    }
    let mut errors = errors.to_vec();
    if !complete && has_bar {
        let missing = ROLES.into_iter().filter(|role| !report.contains_key(*role))
            .collect::<Vec<_>>().join(", ");
        errors.push(format!("冒烟验证超时，未收到窗口报告：{missing}"));
    }
    Some(json!({
        "ok": complete && has_bar && errors.is_empty(),
        "windows": report,
        "island": report.get("island").cloned().unwrap_or(Value::Null),
        "bar": report.get("bar").cloned().unwrap_or(Value::Null),
        "errors": errors,
    }))
}

pub fn run(profile: PathBuf, hidden: bool, smoke: bool, isolated: bool) -> Result<ExitAction, String> {
    native::initialize();
    // A native-only startup has no WebView to initialize COM for WIC.
    use windows::Win32::System::Com::{CoInitializeEx,CoUninitialize,COINIT_APARTMENTTHREADED};
    struct UiApartment;
    impl Drop for UiApartment {fn drop(&mut self){unsafe{CoUninitialize()}}}
    let _apartment=unsafe{CoInitializeEx(None,COINIT_APARTMENTTHREADED)}.is_ok().then(||UiApartment);
    fs::create_dir_all(&profile).map_err(|e| e.to_string())?;
    let name = native::controller_title(&profile.canonicalize().map_err(|e| e.to_string())?);
    let lock = unsafe {
        windows_sys::Win32::System::Threading::CreateMutexW(
            std::ptr::null(),
            0,
            native::wide(&name).as_ptr(),
        )
    };
    if lock.is_null() {
        return Err(io::Error::last_os_error().to_string());
    }
    let already_running = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    let _instance = unsafe { OwnedHandle::from_raw_handle(lock) };
    if already_running {
        unsafe {
            let hw = FindWindowW(
                native::wide("XingXu.Rust.Window").as_ptr(),
                native::wide(&name).as_ptr(),
            );
            if !hw.is_null() {
                PostMessageW(hw, native::SHOW_CC, 0, 0);
            }
        }
        return Ok(ExitAction::Quit);
    }
    let controller =
        Window::new("control", &name, native::rect(0, 0, 1, 1)).map_err(|e| e.to_string())?;
    unsafe {
        windows_sys::Win32::System::RemoteDesktop::WTSRegisterSessionNotification(controller.0, 0);
    }
    let ds = native::displays();
    if ds.is_empty() {
        return Err("Windows 没有返回显示器".into());
    }
    let width = ds[0].dip(ds[0].work.right - ds[0].work.left);
    let legacy = PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("XingXu");
    let file = profile.join("config.json");
    let existing = file.try_exists().map_err(|e| e.to_string())?;
    let (mut state, recovering_config) = if existing {
        config::read_startup(&profile, width)
    } else if !isolated && legacy.join("config.json").exists() {
        match config::copy_legacy(&profile, &legacy, width) {
            Ok(state) => Ok((state, false)),
            Err(err) if config::damaged(&err) => Ok((config::defaults(width), false)),
            Err(err) => Err(err),
        }
    } else {
        Ok((config::defaults(width), false))
    }
    .map_err(|e| e.to_string())?;
    if existing && !isolated && !recovering_config {
        if let Err(e) = config::repair_legacy(&profile, &legacy, &mut state) {
            native::warn(&format!("未能迁移旧版图片，已保留原配置。{e}"));
        }
    }
    let mut assets = crate::asset_cache::Cache::default();
    if !existing {
        assets.refresh(&profile, &mut state);
        config::save(&profile, &state).map_err(|e| e.to_string())?;
    }
    if !isolated && !recovering_config {
        crate::mailbox::migrate_legacy_secrets(&profile, &legacy, &state["island"]["mailboxes"]);
    }
    let mut roots = vec![
        profile.join("img"),
        profile.join("icons"),
        profile.join("tmp"),
        profile.join("tmp/clips"),
    ];
    if !isolated {
        roots.extend(["icons", "img"].map(|n| legacy.join(n)));
    }
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    unsafe {
        PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE);
    }
    let (tx, rx) = mpsc::channel();
    let bus = Bus {
        sender: tx,
        queued: Default::default(),
        thread: unsafe { GetCurrentThreadId() },
    };
    let services = Services::new(&profile);
    let wall = services.wallpaper();
    let mut app = App {
        state,
        recovering_config,
        revision:0,
        backup:None,
        profile: profile.clone(),
        panes: HashMap::new(),
        ds,
        bus,
        next: 1,
        undo: HashMap::new(),
        assets,
        gesture: None,
        tab: String::new(),
        bar_failed:false,native_failed:false,island_detail:None,
        island_move: None,
        coach_offset: None,
        services,
        ctx: None,
        environment: None,
        private_web: None,
        web_fallback: false,
        controller,
        smoke,
        report: HashMap::new(),
        // Compact transient startup allocations once, after panes have settled.
        cc_closed: hidden.then(Instant::now),
        errors: vec![],
        start: Instant::now(),
        quit: false,
        wall: Rc::new(RefCell::new(wall)),
        live_wallpapers: HashSet::new(),
        wall_checked: None,
        roots,
        last_tick: Instant::now(),
        last_reading: 0,
        last_sample: 0,
        last_widget_use: Instant::now(),
        last_pointer: native::cursor(),
        last_motion: Instant::now(),
        cc_page: "home".into(),
        coach: 0,
        island_access: IslandAccess::Normal,
        isolated,
        pause_reasons: 0,
        system_light: crate::taskbar::system_light(),
    };
    let mut foreground = native::ForegroundWatch::new(app.controller.0);
    (app.services.active_window, app.services.foreground) = foreground.refresh();
    let icon = profile.join("tmp/xingxu.ico");
    config::atomic(&icon, include_bytes!("../../assets/icon.ico")).map_err(|e| e.to_string())?;
    let tray = if smoke {
        None
    } else {
        Some(
            native::Tray::new(app.controller.0, &icon, !isolated)
                .map_err(|e| format!("无法创建星叙托盘图标：{e}"))?,
        )
    };
    if !hidden || smoke {
        app.create("cc", "")?;
    }
    app.sync("")?;
    let mut interval = 0;
    let mut timer = 0;
    while !app.quit && !native::shutdown_requested() {
        // After sync, a skipped bar can never send ready. Check before blocking on GetMessage.
        if smoke {
            if let Some(mut report) = smoke_result(
                &app.report, &app.errors, app.panes.contains_key("bar"), app.start.elapsed(),
            ) {
                report["webview2"] = json!(wry::webview_version().unwrap_or_default());
                report["displays"] = app.env("cc")["displays"].clone();
                let path = profile.join("smoke.json");
                config::atomic(&path, report.to_string().as_bytes()).map_err(|e| e.to_string())?;
                if report["ok"] != true {
                    return Err(format!("页面验证失败，详见 {}", path.display()));
                }
                break;
            }
        }
        if foreground.pending() {
            (app.services.active_window, app.services.foreground) = foreground.refresh();
            app.refresh_foreground_visibility();
        }
        let desired = if app.pause_reasons != 0 || !app.panes.keys().any(|k| k != "cc") {
            950
        } else if app.gesture.is_some() || app.island_move.is_some()
            || app.last_motion.elapsed() < Duration::from_millis(1400)
            || app.panes.values().any(|p|p.hit["capture"]==true) {
            32
        } else {
            72
        };
        if desired != interval {
            if timer != 0 {
                unsafe {
                    KillTimer(null_mut(), timer);
                }
            }
            interval = desired;
            timer = unsafe { SetTimer(null_mut(), 0, desired, None) };
        }
        if let Some(island)=app.panes.get_mut("island").and_then(|p|p.island.as_mut()){
            match island.step(){
                Ok(true)=>continue,
                Ok(false)=>{},
                Err(e)=>{
                    app.island_failure(&e.to_string());
                    app.sync("")?;
                    continue;
                }
            }
        }
        let rc = unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) };
        if rc <= 0 {
            break;
        }
        if matches!(msg.message,WM_LBUTTONUP|WM_RBUTTONUP|WM_MBUTTONUP){
            use crate::bar_native::Action;
            if let Some((owner,action))=app.panes.get_mut("bar").filter(|p|p.window.0==msg.hwnd&&p.visible).and_then(|p|{
                let action=p.bar.as_mut()?.click(msg.lParam as i16 as i32,(msg.lParam>>16) as i16 as i32,msg.message)?;
                Some((p.serial,action))
            }){
                match action{
                    Action::Settings(id)=>app.create("cc",&format!("tbw:{id}"))?,
                    Action::Focus=>app.command("bar",owner,0,"focusTodos",&json!([])),
                    Action::ToggleLyrics=>app.command("bar",owner,0,"toggleLyrics",&json!([])),
                    Action::Media=>app.media_action("play"),
                    Action::Weather(city)=>{
                        let src=string(&app.state["settings"]["wxSrc"]).to_owned();
                        app.weather_request(&city,&src,None);
                    }
                }
                continue
            }
        }
        if !msg.hwnd.is_null() && app.panes.get("island").is_some_and(|p|p.window.0==msg.hwnd&&p.island.is_some()){
            app.island_input(&msg)?;
            if !app.panes.get("island").is_some_and(|p|p.window.0==msg.hwnd){continue;}
        }
        if msg.hwnd.is_null() {
            system::thread_message(&mut app, &msg, &rx, tray.as_ref(), &mut foreground)?;
        } else {
            unsafe {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
    unsafe {
        KillTimer(null_mut(), timer);
    }
    // Never abandon an in-flight atomic export or asset extraction on normal shutdown.
    if let Some(worker)=app.backup.take(){let _=worker.join();}
    if native::restart_requested() {
        let visible = app.panes.get("cc").is_some_and(|p| unsafe {
            IsWindowVisible(p.window.0) != 0 && IsIconic(p.window.0) == 0
        });
        Ok(ExitAction::Restart { hidden: !visible })
    } else {
        Ok(ExitAction::Quit)
    }
}
