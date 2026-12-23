mod colors;
use crate::{config, native::wide};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::{
    fs, io,
    mem::{size_of, zeroed},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    System::{Diagnostics::ToolHelp::*, Threading::*},
    UI::WindowsAndMessaging::*,
};
pub fn binary(folder: &str, name: &str) -> io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    let dir = exe.parent().ok_or_else(|| config::invalid("无法定位星叙安装目录"))?;
    Ok(dir.join(folder).join(name))
}
pub fn process_path(pid: u32) -> Option<PathBuf> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut b = vec![0u16; 32768];
        let mut n = b.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, b.as_mut_ptr(), &mut n);
        CloseHandle(h);
        (ok != 0).then(|| PathBuf::from(String::from_utf16_lossy(&b[..n as usize])))
    }
}
fn running() -> Option<(u32, PathBuf)> {
    unsafe {
        let h = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if h == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut e: PROCESSENTRY32W = zeroed();
        e.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(h, &mut e);
        let mut found = None;
        while ok != 0 {
            let n = String::from_utf16_lossy(
                &e.szExeFile[..e.szExeFile.iter().position(|w| *w == 0).unwrap_or(260)],
            );
            if n.eq_ignore_ascii_case("TranslucentTB.exe") {
                found = process_path(e.th32ProcessID).map(|p| (e.th32ProcessID, p));
                if found.is_some() {
                    break;
                }
            }
            ok = Process32NextW(h, &mut e);
        }
        CloseHandle(h);
        found
    }
}
fn store_config() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
        .join("Packages/28017CharlesMilette.TranslucentTB_v826wp6bftszj/RoamingState/settings.json")
}
fn cfg_of(exe: &Path) -> PathBuf {
    if exe
        .to_string_lossy()
        .to_ascii_lowercase()
        .contains("\\windowsapps\\")
    {
        store_config()
    } else {
        exe.with_file_name("settings.json")
    }
}
fn prepare_portable(dir: &Path, cache: &Path) -> io::Result<()> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::FILE_WRITE_ATTRIBUTES;
    for name in ["ExplorerTAP.dll", "ExplorerHooks.dll"] {
        let source = dir.join(name);
        let cached = cache.join(name);
        let saved = match fs::symlink_metadata(&cached) {
            Ok(meta) => meta,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        let supplied = fs::symlink_metadata(&source)?;
        if !saved.is_file() || !supplied.is_file() || saved.len() != supplied.len() {
            continue;
        }
        let cached_time = saved.modified()?;
        if supplied.modified()? > cached_time && fs::read(&source)? == fs::read(&cached)? {
            // The portable helper uses update_existing. Identical installation
            // copies must not trigger replacement of Explorer's in-use DLL.
            fs::OpenOptions::new()
                .access_mode(FILE_WRITE_ATTRIBUTES)
                .open(source)?
                .set_modified(cached_time)?;
        }
    }
    Ok(())
}
pub fn system_light() -> bool {
    use windows_sys::Win32::System::Registry::*;
    let mut value = 0u32;
    let mut size = size_of::<u32>() as u32;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize").as_ptr(),
            wide("SystemUsesLightTheme").as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&mut value as *mut u32).cast(),
            &mut size,
        ) == 0
            && value != 0
    }
}
pub fn theme_hint(tb: &Value) -> Value {
    let color = tb["c1"].as_str().unwrap_or("").trim_start_matches('#');
    let rgb = if color.len() == 6 {
        u32::from_str_radix(color, 16).unwrap_or(0x2b2840)
    } else {
        0x2b2840
    };
    let brightness = 299 * (rgb >> 16) + 587 * ((rgb >> 8) & 255) + 114 * (rgb & 255);
    let translucent = matches!(tb["fill"].as_str(), Some("clear" | "translucent" | "blur"));
    let light =
        (!translucent || tb["op"].as_f64().unwrap_or(60.) >= 35.).then_some(brightness > 150000);
    json!({"light":light, "color":format!("#{rgb:06X}"), "translucent":translucent})
}
fn appearance(s: &Value, normal: bool) -> Value {
    let rgb = s["c1"]
        .as_str()
        .unwrap_or("#2b2840")
        .trim_start_matches('#');
    let rgb = if rgb.len() == 6 && rgb.bytes().all(|b| b.is_ascii_hexdigit()) {
        rgb
    } else {
        "2b2840"
    };
    let mode = match s["fill"].as_str() {
        Some("translucent" | "blur") => "acrylic",
        Some("clear") => "clear",
        _ => "opaque",
    };
    let alpha = if mode == "opaque" {
        255
    } else {
        (2.55 * s["op"].as_f64().unwrap_or(60.).clamp(0., 100.)).round() as u8
    };
    let off = json!({"enabled":false});
    json!({"desktop_appearance":{"accent":mode,"color":if mode=="clear" {"#00000000".to_owned()} else {format!("#{rgb}{alpha:02X}")},"show_peek":true,"show_line":false},"visible_window_appearance":off,"maximized_window_appearance":if normal{json!({"enabled":true,"accent":"normal","show_peek":true,"show_line":true,"rules":{"window_class":{},"window_title":{},"process_name":{}}})}else{off.clone()},"start_opened_appearance":off,"search_opened_appearance":off,"task_view_opened_appearance":off,"battery_saver_appearance":off,"hide_tray":true,"disable_saving":true,"verbosity":"warn"})
}
pub struct Taskbar {
    #[cfg(test)] fixture:Option<PathBuf>,
    journal: PathBuf,
    colors: PathBuf,
    last: Value,
    child: Option<Child>,
    pub error: Option<String>,
    active: bool,
    reapply_at: Option<Instant>,
    closing_until: Option<Instant>,
}
fn post_helper(pid: u32, class: &str, message: u32) -> bool {
    if message == 0 { return false; }
    let class = wide(class);
    unsafe {
        for parent in [std::ptr::null_mut(), HWND_MESSAGE] {
            let mut window = std::ptr::null_mut();
            loop {
                window = FindWindowExW(parent, window, class.as_ptr(), std::ptr::null());
                if window.is_null() { break; }
                let mut owner = 0;
                GetWindowThreadProcessId(window, &mut owner);
                if owner == pid && PostMessageW(window, message, 0, 0) != 0 { return true; }
            }
        }
    }
    false
}
impl Taskbar {
    pub fn new(dir: &Path) -> Self {
        Self {
            #[cfg(test)] fixture:None,
            journal: dir.join("rust-taskbar-backup.json"),
            colors: dir.join("rust-taskbar-colors.json"),
            last: Value::Null,
            child: None,
            error: None,
            active: false,
            reapply_at: None,
            closing_until: None,
        }
    }
    pub fn restore(&mut self) -> io::Result<()> {
        self.reapply_at = None;
        self.closing_until = None;
        let colors = colors::sync(&self.colors, colors::Mode::Restore);
        self.last = Value::Null;
        let ttb = self.restore_ttb();
        colors.and(ttb)
    }
    fn restore_ttb(&mut self) -> io::Result<()> {
        let raw = match fs::read(&self.journal) {
            Ok(v) => v,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e),
        };
        let j: Value = serde_json::from_slice(&raw)?;
        let exe = PathBuf::from(j["exe"].as_str().unwrap_or(""));
        let path = cfg_of(&exe);
        if !exe.is_absolute()
            || !exe
                .file_name()
                .is_some_and(|s| s.eq_ignore_ascii_case("TranslucentTB.exe"))
            || !exe.is_file()
        {
            return Err(config::invalid("找不到备份关联的 TranslucentTB 程序"));
        }
        match j.get("before") {
            Some(Value::String(b)) => config::atomic(
                &path,
                &STANDARD
                    .decode(b)
                    .map_err(|_| config::invalid("任务栏备份无效"))?,
            )?,
            Some(Value::Null) => {
                if path.is_file() {
                    fs::remove_file(&path)?
                }
            }
            _ => return Err(config::invalid("任务栏备份缺少原始配置")),
        }
        let owned = j["owned"].as_u64().unwrap_or(0) as u32;
        if owned != 0
            && process_path(owned).is_some_and(|p| p == exe)
            && binary("ttb", "TranslucentTB.exe").is_ok_and(|bundled| exe == bundled)
        {
            unsafe extern "system" fn close(hwnd: HWND, p: LPARAM) -> BOOL {
                unsafe {
                    let mut pid = 0;
                    GetWindowThreadProcessId(hwnd, &mut pid);
                    if pid == p as u32 {
                        PostMessageW(hwnd, WM_CLOSE, 0, 0);
                    }
                    1
                }
            }
            unsafe {
                EnumWindows(Some(close), owned as isize);
            }
            if let Some(mut child) = self.child.take() {
                for _ in 0..10 {
                    if child.try_wait()?.is_some() {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(30));
                }
                if child.try_wait()?.is_none() {
                    child.kill()?;
                    child.wait()?;
                }
            }
        }
        fs::remove_file(&self.journal)?;
        self.active = false;
        Ok(())
    }
    pub fn sync(&mut self, s: &Value) {
        let on = s["on"]["tb"] == true;
        if !on {
            self.reapply_at = None;
            self.closing_until = None;
            if self.active || self.colors.is_file() || self.journal.is_file() {
                self.error = self.restore().err().map(|e| e.to_string());
            } else {
                self.last = Value::Null;
                self.error = None;
            }
            return;
        }
        let cfg = appearance(&s["tb"], s["settings"]["tbFullNormal"] != false);
        let hint = theme_hint(&s["tb"]);
        let theme = (s["settings"]["tbSysTheme"] == true).then(||hint["light"].as_bool()).flatten();
        let signature = json!([cfg, theme, s["tb"]["fill"]]);
        let now = Instant::now();
        let heal = self.reapply_at.is_some_and(|at| now >= at);
        if heal { self.reapply_at = None; }
        if let Some(deadline) = self.closing_until {
            if let Some(child) = self.child.as_mut() {
                match child.try_wait() {
                    Ok(None) if now < deadline => return,
                    Ok(None) => {
                        if let Err(e) = child.kill().and_then(|_| child.wait().map(|_| ())) {
                            self.error = Some(format!("任务栏助手重启失败：{e}"));
                            self.closing_until = None;
                            return;
                        }
                    }
                    Err(e) => {
                        self.error = Some(e.to_string());
                        self.closing_until = None;
                        return;
                    }
                    Ok(Some(_)) => {}
                }
            }
            self.child = None;
            self.closing_until = None;
            self.last = Value::Null;
        }
        if self.last == signature && !heal {
            return;
        }
        self.last = signature;
        let previous_child = self.child.as_ref().map(Child::id);
        self.error = match self.apply(cfg) {
            Ok(existing) => {
                if heal {
                    if let Some(child) = &self.child {
                        if previous_child == Some(child.id()) {
                            post_helper(child.id(), "TrayWindow", WM_CLOSE);
                            self.closing_until = Some(now + Duration::from_millis(4500));
                        }
                    } else if let Some(pid) = existing {
                        let refresh = unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) };
                        post_helper(pid, "TTB_WorkerWindow", refresh);
                    }
                }
                colors::sync(&self.colors,theme.map(colors::Mode::Theme).unwrap_or(colors::Mode::Restore)).err().map(|e|e.to_string())
            }
            Err(ttb) => {
                let restore = self.restore_ttb().err();
                match colors::sync(&self.colors,colors::Mode::Fallback(&s["tb"])) {
                    Ok(()) => Some(format!("已切换到 Windows 任务栏配色（{ttb}）{}",restore.map(|e|format!("，助手配置还原失败：{e}")).unwrap_or_default())),
                    Err(e) => Some(format!("任务栏助手：{ttb}；系统配色：{e}")),
                }
            }
        };
    }
    fn apply(&mut self, cfg: Value) -> io::Result<Option<u32>> {
        if let Some(child) = &mut self.child {
            if child.try_wait()?.is_some() {
                self.child = None;
            }
        }
        #[cfg(test)]
        let run=self.fixture.clone().map(|f|(std::process::id(),f)).or_else(running);
        #[cfg(not(test))]
        let run = running();
        let exe = match &run {
            Some((_, p)) => p.clone(),
            None => binary("ttb", "TranslucentTB.exe")?,
        };
        let dir = exe.parent().ok_or_else(|| config::invalid("无法定位 TranslucentTB 目录"))?;
        if !exe.is_file() {
            return Err(config::invalid("未找到 TranslucentTB"));
        }
        if run.is_none() {
            prepare_portable(
                dir,
                &std::env::temp_dir().join("TranslucentTB"),
            )?;
        }
        let path = cfg_of(&exe);
        let mut j = if self.active {
            let j: Value = serde_json::from_slice(&fs::read(&self.journal)?)?;
            if j["exe"] != json!(exe) {
                return Err(config::invalid("当前运行的任务栏助手已变化"));
            }
            j
        } else {
            if self.journal.exists() {
                self.restore_ttb()?
            }
            let orig = match fs::read(&path) {
                Ok(bytes) => Some(STANDARD.encode(bytes)),
                Err(e) if e.kind() == io::ErrorKind::NotFound => None,
                Err(e) => return Err(e),
            };
            let j = json!({"before":orig,"exe":exe,"owned":0});
            config::atomic(&self.journal, &serde_json::to_vec(&j)?)?;
            self.active = true;
            j
        };
        config::atomic(&path, &serde_json::to_vec_pretty(&cfg)?)?;
        if run.is_none() && self.child.is_none() {
            let c = Command::new(&exe)
                .current_dir(dir)
                .creation_flags(0x08000000)
                .stdin(Stdio::null())
                .spawn()?;
            j["owned"] = json!(c.id());
            self.child = Some(c);
            config::atomic(&self.journal, &serde_json::to_vec(&j)?)?;
        }
        Ok(run.map(|(pid,_)|pid))
    }
    pub fn force_reapply(&mut self, state:&Value) {
        if state["on"]["tb"] == true {
            self.invalidate();
            self.sync(state);
        }
    }
    pub fn invalidate(&mut self) {
        self.reapply_at = Some(Instant::now());
    }
    pub fn schedule_reapply(&mut self, now: Instant) {
        self.reapply_at = Some(now + Duration::from_millis(600));
    }
}
impl Drop for Taskbar {
    fn drop(&mut self) {
        if self.active || self.colors.is_file() {
            let _ = self.restore();
        }
    }
}
pub fn autostart(enabled: bool) -> io::Result<()> {
    use windows_sys::Win32::System::Registry::*;
    unsafe {
        let mut h = std::ptr::null_mut();
        let subkey = wide(r"Software\Microsoft\Windows\CurrentVersion\Run");
        let rc = if enabled {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                0,
                std::ptr::null(),
                0,
                KEY_SET_VALUE,
                std::ptr::null(),
                &mut h,
                std::ptr::null_mut(),
            )
        } else {
            RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_SET_VALUE, &mut h)
        };
        if !enabled && rc == 2 {
            return Ok(());
        }
        if rc != 0 {
            return Err(io::Error::from_raw_os_error(rc as i32));
        }
        let name = wide("XingXu-Rust");
        let rc = if enabled {
            let value = wide(format!(
                "\"{}\" --hidden",
                std::env::current_exe()?.display()
            ));
            RegSetValueExW(
                h,
                name.as_ptr(),
                0,
                REG_SZ,
                value.as_ptr().cast(),
                (value.len() * 2) as u32,
            )
        } else {
            RegDeleteValueW(h, name.as_ptr())
        };
        RegCloseKey(h);
        if rc != 0 && rc != 2 {
            return Err(io::Error::from_raw_os_error(rc as i32));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recovery_writes_through_cache_after_resume_and_tray_command(){
        let dir=std::env::temp_dir().join(format!("xx-refresh-{}-{}",std::process::id(),config::now()));
        fs::create_dir(&dir).unwrap();
        let exe=dir.join("TranslucentTB.exe");
        fs::write(&exe,[]).unwrap();
        let path=cfg_of(&exe);
        let mut t=Taskbar::new(&dir);
        t.fixture=Some(exe);
        let s=json!({"on":{"tb":true},"tb":{"fill":"clear","c1":"#f3ece0"}});
        t.sync(&s);
        assert!(t.error.is_none());
        for tray in [false,true]{
            fs::write(&path,b"stale").unwrap();
            t.sync(&s);
            assert_eq!(fs::read(&path).unwrap(),b"stale");
            if tray {t.force_reapply(&s)}else{
                t.schedule_reapply(Instant::now()-Duration::from_millis(601));
                t.sync(&s);
            }
            let cfg:Value=serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            assert_eq!(cfg["desktop_appearance"]["color"],"#00000000");
        }
        t.restore().unwrap();
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn clear_discards_light_rgb_and_opacity() {
        for (fill,color) in [("clear","#00000000"),("blur","#f3ece066"),("opaque","#f3ece0FF")] {
            assert_eq!(appearance(&json!({"fill":fill,"c1":"#f3ece0","op":40}),true)["desktop_appearance"]["color"],color);
        }
    }
    #[test]
    fn display_recovery_coalesces_and_only_signals_the_selected_helper() {
        let dir = std::env::temp_dir().join(format!("xingxu-recovery-fixture-{}", config::now()));
        let mut taskbar = Taskbar::new(&dir);
        let now = Instant::now();
        taskbar.schedule_reapply(now);
        taskbar.schedule_reapply(now + Duration::from_secs(2));
        assert_eq!(taskbar.reapply_at, Some(now + Duration::from_millis(2600)));
        taskbar.sync(&json!({"on":{"tb":false}}));
        assert!(taskbar.reapply_at.is_none());
        unsafe {
            use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
            let class = wide(format!("XingXuTaskbarRecoveryFixture-{}",std::process::id()));
            let module = GetModuleHandleW(std::ptr::null());
            let wc = WNDCLASSW {
                lpfnWndProc: Some(DefWindowProcW), hInstance:module, lpszClassName:class.as_ptr(), ..zeroed()
            };
            assert_ne!(RegisterClassW(&wc), 0);
            let hwnd = CreateWindowExW(0,class.as_ptr(),std::ptr::null(),0,0,0,0,0,
                HWND_MESSAGE,std::ptr::null_mut(),module,std::ptr::null());
            assert!(!hwnd.is_null());
            let name = String::from_utf16_lossy(&class[..class.len()-1]);
            let refresh = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
            assert!(!post_helper(0, &name, refresh));
            assert!(post_helper(std::process::id(), &name, refresh));
            let mut msg = zeroed();
            assert_ne!(PeekMessageW(&mut msg,hwnd,refresh,refresh,PM_REMOVE),0);
            assert_eq!(msg.hwnd,hwnd);
            DestroyWindow(hwnd);
            UnregisterClassW(class.as_ptr(),module);
        }
    }
    #[test]
    fn portable_copy_only_aligns_matching_newer_files() {
        use std::time::{Duration, SystemTime};
        let dir = std::env::temp_dir().join(format!(
            "xingxu-ttb-copy-{}-{}",
            std::process::id(),
            config::now()
        ));
        let cache = dir.join("cache");
        fs::create_dir_all(&cache).unwrap();
        let old = SystemTime::UNIX_EPOCH + Duration::from_secs(1_600_000_000);
        let new = old + Duration::from_secs(3600);
        for (name, bytes) in [("ExplorerTAP.dll", b"same"), ("ExplorerHooks.dll", b"diff")] {
            let a = dir.join(name);
            let b = cache.join(name);
            fs::write(&a, b"same").unwrap();
            fs::write(&b, bytes).unwrap();
            fs::File::options()
                .write(true)
                .open(a)
                .unwrap()
                .set_modified(new)
                .unwrap();
            fs::File::options()
                .write(true)
                .open(b)
                .unwrap()
                .set_modified(old)
                .unwrap();
        }
        prepare_portable(&dir, &cache).unwrap();
        prepare_portable(&dir, &cache).unwrap();
        assert_eq!(
            fs::metadata(dir.join("ExplorerTAP.dll"))
                .unwrap()
                .modified()
                .unwrap(),
            old
        );
        assert_eq!(
            fs::metadata(dir.join("ExplorerHooks.dll"))
                .unwrap()
                .modified()
                .unwrap(),
            new
        );
        assert_eq!(fs::read(cache.join("ExplorerHooks.dll")).unwrap(), b"diff");
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn journal_restores_exact_bytes_and_rejects_incomplete_backup() {
        let dir = std::env::temp_dir().join(format!(
            "xingxu-ttb-test-{}-{}",
            std::process::id(),
            config::now()
        ));
        fs::create_dir(&dir).unwrap();
        let exe = dir.join("TranslucentTB.exe");
        fs::write(&exe, []).unwrap();
        let path = cfg_of(&exe);
        let mut t = Taskbar::new(&dir);
        fs::write(&path, b"current").unwrap();
        fs::write(&t.journal, json!({"exe":exe,"owned":0}).to_string()).unwrap();
        assert!(t.restore().is_err());
        assert_eq!(fs::read(&path).unwrap(), b"current");
        let original = b"\xef\xbb\xbf{}\r\n";
        fs::write(
            &t.journal,
            json!({"exe":exe,"owned":0,"before":STANDARD.encode(original)}).to_string(),
        )
        .unwrap();
        t.restore().unwrap();
        assert_eq!(fs::read(&path).unwrap(), original);
        fs::write(
            &t.journal,
            json!({"exe":exe,"owned":0,"before":null}).to_string(),
        )
        .unwrap();
        t.restore().unwrap();
        assert!(!path.exists() && !t.journal.exists());
        fs::remove_dir_all(dir).unwrap();
    }
}
